// SPDX-License-Identifier: MIT
#include "xcaf.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <map>
#include <functional>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>

#include <BRep_Builder.hxx>
#include <TCollection_AsciiString.hxx>
#include <TDF_Tool.hxx>
#include <gp_Mat.hxx>
#include <gp_XYZ.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Message_PrinterOStream.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_Sequence.hxx>
#include <Quantity_Color.hxx>
#include <Quantity_ColorRGBA.hxx>
#include <TDF_Label.hxx>
#include <TDataStd_Name.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <UnitsMethods_LengthUnit.hxx>
#include <XCAFApp_Application.hxx>
#include <XCAFDoc_ColorTool.hxx>
#include <XCAFDoc_ColorType.hxx>
#include <XCAFDoc_DocumentTool.hxx>
#include <XCAFDoc_ShapeTool.hxx>
#include <XCAFDoc_VisMaterial.hxx>
#include <XCAFDoc_VisMaterialTool.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace mitcad::io {

double millimeters(LengthUnit unit) {
  switch (unit) {
  case LengthUnit::Millimeter:
    return 1.0;
  case LengthUnit::Centimeter:
    return 10.0;
  case LengthUnit::Meter:
    return 1000.0;
  case LengthUnit::Inch:
    return 25.4;
  case LengthUnit::Foot:
    return 304.8;
  }
  return 1.0;
}

bool Placement::is_identity() const {
  for (std::size_t r = 0; r < 3; ++r) {
    for (std::size_t c = 0; c < 3; ++c) {
      if (std::abs(rotation[r][c] - (r == c ? 1.0 : 0.0)) > 1e-12) {
        return false;
      }
    }
    if (std::abs(translation[r]) > 1e-12) {
      return false;
    }
  }
  return true;
}

void silence_occt_messages() {
  Message::DefaultMessenger()->RemovePrinters(STANDARD_TYPE(Message_PrinterOStream));
}

namespace detail {

std::unique_lock<std::mutex> exchange_lock() {
  static std::mutex mutex;
  return std::unique_lock<std::mutex>(mutex);
}

occ::handle<TDocStd_Document> new_document() {
  // Not registered in the application, so it needs no closing.
  occ::handle<TDocStd_Document> document = new TDocStd_Document("MDTV-XCAF");
  XCAFApp_Application::GetApplication()->InitDocument(document);
  XCAFDoc_DocumentTool::SetLengthUnit(document, 1.0, UnitsMethods_LengthUnit_Millimeter);
  return document;
}

void read_operation(const char* operation, const std::string& format, const std::string& path,
                    const std::function<void()>& read) {
  try {
    geometry::run_operation(operation, read);
  } catch (const Cancelled&) {
    throw;
  } catch (const geometry::Cancelled&) {
    throw;
  } catch (const std::runtime_error& failure) {
    const std::string what = failure.what();
    // An allocation that failed stays "out of memory" for the model
    // (KernelError::OUT_OF_MEMORY).
    const bool memory = what.size() >= 13 && what.compare(what.size() - 13, 13, "out of memory") == 0;
    const std::string message = "the " + format + " file could not be read" + (memory ? ": out of memory" : "");
    throw Error(geometry::placed_error(message, "cannot read " + format + " file " + path + ": " + what));
  }
}

std::string utf8(const TCollection_ExtendedString& text) {
  // ToUTF8CString also writes the terminating null.
  std::string result(static_cast<std::size_t>(text.LengthOfCString()) + 1, '\0');
  char* buffer = result.data();
  const int length = text.ToUTF8CString(buffer);
  result.resize(static_cast<std::size_t>(length));
  return result;
}

TCollection_ExtendedString extended(const std::string& utf8_text) {
  return TCollection_ExtendedString(utf8_text.c_str(), true);
}

std::string file_stem(const std::string& path) {
  const std::size_t slash = path.find_last_of("/\\");
  std::string name = slash == std::string::npos ? path : path.substr(slash + 1);
  const std::size_t dot = name.find_last_of('.');
  if (dot != std::string::npos && dot > 0) {
    name.resize(dot);
  }
  return name;
}

void require_shapes(const std::vector<Body>& bodies) {
  if (bodies.empty()) {
    throw Error("nothing to write: no bodies");
  }
  for (const Body& body : bodies) {
    if (body.shape.IsNull()) {
      throw Error("body '" + body.name + "' has no shape");
    }
  }
}

namespace {

Quantity_Color occt_color(const Color& color) {
  return Quantity_Color(color.r, color.g, color.b, Quantity_TOC_sRGB);
}

// The faces of `body` coloured on their own (Body::face_colors), each a
// sub-shape of `label` (whose shape holds the body's shape) with its
// surface colour (mitcad#2313); indices past the body's faces are left
// out.
void add_face_colors(const occ::handle<XCAFDoc_ShapeTool>& shapes, const occ::handle<XCAFDoc_ColorTool>& colors,
                     const TDF_Label& label, const Body& body) {
  if (body.face_colors.empty()) {
    return;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(body.shape, TopAbs_FACE, faces);
  for (const FaceColor& face_color : body.face_colors) {
    if (face_color.face >= static_cast<std::size_t>(faces.Extent())) {
      continue;
    }
    const TopoDS_Shape& face = faces(static_cast<int>(face_color.face) + 1);
    TDF_Label sub;
    if (!shapes->FindSubShape(label, face, sub)) {
      sub = shapes->AddSubShape(label, face);
    }
    if (!sub.IsNull()) {
      colors->SetColor(sub, occt_color(face_color.color), XCAFDoc_ColorSurf);
    }
  }
}

// A body's shape as a new label of the document, with its name, its
// colour and its faces' own colours.
TDF_Label add_body(const occ::handle<XCAFDoc_ShapeTool>& shapes, const occ::handle<XCAFDoc_ColorTool>& colors,
                   const Body& body) {
  const TDF_Label label = shapes->AddShape(body.shape, false);
  if (!body.name.empty()) {
    TDataStd_Name::Set(label, extended(body.name));
  }
  if (body.color) {
    colors->SetColor(label, occt_color(*body.color), XCAFDoc_ColorSurf);
  }
  add_face_colors(shapes, colors, label, body);
  return label;
}

} // namespace

void add_bodies(const occ::handle<TDocStd_Document>& document, const std::vector<Body>& bodies) {
  const occ::handle<XCAFDoc_ShapeTool> shapes = XCAFDoc_DocumentTool::ShapeTool(document->Main());
  const occ::handle<XCAFDoc_ColorTool> colors = XCAFDoc_DocumentTool::ColorTool(document->Main());
  for (const Body& body : bodies) {
    add_body(shapes, colors, body);
  }
}

TopLoc_Location location(const Placement& placement) {
  const auto& r = placement.rotation;
  const auto& t = placement.translation;
  // The rotation's columns are where it turns the axes.
  const gp_Ax3 frame(gp_Pnt(t[0], t[1], t[2]), gp_Dir(r[0][2], r[1][2], r[2][2]),
                     gp_Dir(r[0][0], r[1][0], r[2][0]));
  gp_Trsf trsf;
  trsf.SetDisplacement(gp_Ax3(), frame);
  return TopLoc_Location(trsf);
}

bool placed(const Body& body) {
  return body.placements.size() > 1 || (body.placements.size() == 1 && !body.placements.front().is_identity());
}

void add_assembly(const occ::handle<TDocStd_Document>& document, const std::vector<Body>& bodies,
                  const std::string& name) {
  const occ::handle<XCAFDoc_ShapeTool> shapes = XCAFDoc_DocumentTool::ShapeTool(document->Main());
  const occ::handle<XCAFDoc_ColorTool> colors = XCAFDoc_DocumentTool::ColorTool(document->Main());
  const TDF_Label assembly = shapes->NewShape();
  TDataStd_Name::Set(assembly, extended(name));
  const std::vector<Placement> once(1);
  for (const Body& body : bodies) {
    const TDF_Label part = add_body(shapes, colors, body);
    for (const Placement& placement : body.placements.empty() ? once : body.placements) {
      const TDF_Label instance = shapes->AddComponent(assembly, part, location(placement));
      if (!placement.name.empty()) {
        TDataStd_Name::Set(instance, extended(placement.name));
      }
    }
  }
  shapes->UpdateAssemblies();
}

namespace {

// The solids of a shape, located within it as an explorer finds them.
std::vector<TopoDS_Shape> solids_of(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Shape> solids;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    solids.push_back(it.Current());
  }
  return solids;
}

// Whether a body is one solid and nothing beside it, so that it stays
// apart as a solid of a part that holds several (read_step splits a part
// into its solids, and leaves out anything else unless its sheets carry
// names of their own, mitcad#2897).
bool one_solid(const Body& body) {
  return solids_of(body.shape).size() == 1 && !TopExp_Explorer(body.shape, TopAbs_FACE, TopAbs_SOLID).More() &&
         !TopExp_Explorer(body.shape, TopAbs_EDGE, TopAbs_FACE).More();
}

// The items of a shape as the STEP writer makes them of a part's shape
// (mitcad#2897): its solids, then the shells outside any solid and the
// faces outside any shell (each a sheet), located within it as an
// explorer finds them.
std::vector<TopoDS_Shape> items_of(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Shape> items = solids_of(shape);
  for (TopExp_Explorer it(shape, TopAbs_SHELL, TopAbs_SOLID); it.More(); it.Next()) {
    items.push_back(it.Current());
  }
  for (TopExp_Explorer it(shape, TopAbs_FACE, TopAbs_SHELL); it.More(); it.Next()) {
    items.push_back(it.Current());
  }
  return items;
}

// Whether a body is made of solids and sheets only (one shell, or one
// face, each; at least one piece, no edge outside a face), so that each of
// its pieces can be an item of a part that holds several bodies
// (mitcad#2897 for bodies of one piece, mitcad#2958 for several; read_step
// splits such a part into its items when its sheets carry names of their
// own, and makes one body of the items of one name).
bool pieces_only(const Body& body) {
  return !items_of(body.shape).empty() && !TopExp_Explorer(body.shape, TopAbs_EDGE, TopAbs_FACE).More();
}

// Whether a body has several pieces (solids and sheets, mitcad#2958).
bool several_pieces(const Body& body) {
  return items_of(body.shape).size() > 1;
}

// Whether a body has an edge outside its faces: a free curve, as a
// Reference Geometry collection holds (mitcad#3360).
bool free_curves(const Body& body) { return TopExp_Explorer(body.shape, TopAbs_EDGE, TopAbs_FACE).More(); }

// A name without the spaces around it, as the STEP writer writes an
// item's name.
std::string trimmed(const std::string& name) {
  const std::size_t first = name.find_first_not_of(" \t\r\n");
  if (first == std::string::npos) {
    return std::string();
  }
  const std::size_t last = name.find_last_not_of(" \t\r\n");
  return name.substr(first, last - first + 1);
}

// Whether the bodies' pieces can share one part and still be read back
// body by body (mitcad#2958): read_step makes one body of the pieces that
// carry the same name, and splits the sheets off a part only when each
// has a name, so every body but one of a single solid needs a name, and
// no two bodies may have the same one.
bool names_keep_bodies_apart(const std::vector<Body>& bodies) {
  std::vector<std::string> names;
  for (const Body& body : bodies) {
    std::string name = trimmed(body.name);
    if (name.empty()) {
      if (!one_solid(body)) {
        return false;
      }
      continue;
    }
    if (std::find(names.begin(), names.end(), name) != names.end()) {
      return false;
    }
    names.push_back(std::move(name));
  }
  return true;
}

// A body whose pieces include faces outside any shell with each such face
// in a new open shell holding it (the faces themselves unchanged; one face
// alone becomes that shell, several pieces a new compound of them), other
// bodies as they are (mitcad#2897, mitcad#2958). STEP writes a lone face
// as a surface model of one open shell and reads it back as that shell;
// written as a shell, the item found for the face is the surface model,
// which carries the body's name and colour, not the face.
Body faces_as_shells(const Body& body) {
  const std::vector<TopoDS_Shape> items = items_of(body.shape);
  if (std::none_of(items.begin(), items.end(),
                   [](const TopoDS_Shape& item) { return item.ShapeType() == TopAbs_FACE; })) {
    return body;
  }
  BRep_Builder builder;
  std::vector<TopoDS_Shape> pieces;
  for (const TopoDS_Shape& item : items) {
    if (item.ShapeType() != TopAbs_FACE) {
      pieces.push_back(item);
      continue;
    }
    TopoDS_Shell shell;
    builder.MakeShell(shell);
    builder.Add(shell, item);
    shell.Closed(false);
    pieces.push_back(shell);
  }
  Body wrapped = body;
  if (pieces.size() == 1) {
    wrapped.shape = pieces.front();
    return wrapped;
  }
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const TopoDS_Shape& piece : pieces) {
    builder.Add(compound, piece);
  }
  wrapped.shape = compound;
  return wrapped;
}

// Whether a body is written once as it is.
bool unplaced(const Body& body) {
  return body.placements.empty() || (body.placements.size() == 1 && body.placements.front().is_identity());
}

// A body at its one placement (none: as it is), without placements left
// (mitcad#2861: the design's bodies in a coordinate system's frame). The
// moved shape is held by a compound without a location, as XCAF makes a
// part of a located shape an instance of the shape unmoved.
Body at_its_placement(const Body& body) {
  Body moved = body;
  moved.placements.clear();
  if (!unplaced(body)) {
    BRep_Builder builder;
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    builder.Add(compound, body.shape.Moved(location(body.placements.front())));
    moved.shape = compound;
  }
  return moved;
}

// Writes a component tree into a document (add_tree): each definition
// reached from the design once, the instances' definitions before the
// definition that places them.
struct TreeWriter {
  occ::handle<XCAFDoc_ShapeTool> shapes;
  occ::handle<XCAFDoc_ColorTool> colors;
  const StepTree* tree;
  std::string top_name;
  // Per definition: its label once made, and whether it is being made.
  std::vector<TDF_Label> labels;
  std::vector<bool> making;
  std::vector<ItemName> names;

  TreeWriter(const occ::handle<TDocStd_Document>& document, const StepTree& written, std::string name)
      : shapes(XCAFDoc_DocumentTool::ShapeTool(document->Main())),
        colors(XCAFDoc_DocumentTool::ColorTool(document->Main())), tree(&written), top_name(std::move(name)),
        labels(written.definitions.size()), making(written.definitions.size(), false) {}

  // A definition that holds bodies only, each once as it is: one body, or
  // bodies that are each one solid.
  static bool is_part(const StepTree::Definition& definition) {
    if (definition.bodies.empty() || !definition.instances.empty() ||
        !std::all_of(definition.bodies.begin(), definition.bodies.end(), unplaced)) {
      return false;
    }
    // A named body with free curves (a Reference Geometry collection,
    // mitcad#3360), or one the definition asks for (a collection of faces,
    // or of solids and faces, mitcad#3441), alone in a component keeps a
    // product of its own with its name, placed in the component's, rather
    // than taking the component's name.
    if (definition.bodies.size() == 1 && (free_curves(definition.bodies.front()) || definition.body_product) &&
        !trimmed(definition.bodies.front().name).empty()) {
      return false;
    }
    return definition.bodies.size() == 1 ||
           std::all_of(definition.bodies.begin(), definition.bodies.end(), one_solid);
  }

  // Whether the design (definitions[0]) is one top-level part (mitcad#2861):
  // it places no component and holds one body, or bodies made of solids
  // and sheets only (one each, mitcad#2897, or several, mitcad#2958) whose
  // names keep them apart when read back, each once (moved into a
  // coordinate system's frame when one is asked for).
  static bool is_top_part(const StepTree::Definition& definition) {
    if (definition.bodies.empty() || !definition.instances.empty() ||
        std::any_of(definition.bodies.begin(), definition.bodies.end(),
                    [](const Body& body) { return body.placements.size() > 1; })) {
      return false;
    }
    return definition.bodies.size() == 1 ||
           (std::all_of(definition.bodies.begin(), definition.bodies.end(), pieces_only) &&
            names_keep_bodies_apart(definition.bodies));
  }

  // A part named `name` (empty: a single body's own name): its one body's
  // shape (a body of one solid keeps its own name on the solid), or a
  // compound of its bodies' pieces (solids, and on the design's part sheets
  // too, mitcad#2897, a face as a shell holding it), each piece a sub-shape
  // with its body's name and colour (the names are written to the items
  // after the transfer). On the design's part (`top`) a body of several
  // pieces has each of them so too, also when it is the only body
  // (mitcad#2958: read_step makes one body of them again). Each body is at
  // its one placement, if it has one.
  TDF_Label part(const StepTree::Definition& definition, const std::string& name, bool top) {
    std::vector<Body> bodies;
    bodies.reserve(definition.bodies.size());
    for (const Body& body : definition.bodies) {
      bodies.push_back(at_its_placement(body));
    }
    if (bodies.size() == 1 && !(top && several_pieces(bodies.front()) && pieces_only(bodies.front()) &&
                                !trimmed(bodies.front().name).empty())) {
      Body& body = bodies.front();
      if (!body.name.empty() && one_solid(body)) {
        names.push_back(ItemName{solids_of(body.shape).front(), body.name});
      }
      if (!name.empty()) {
        body.name = name;
      }
      return add_body(shapes, colors, body);
    }
    BRep_Builder builder;
    TopoDS_Compound compound;
    builder.MakeCompound(compound);
    std::vector<Body> written;
    written.reserve(bodies.size());
    for (const Body& body : bodies) {
      written.push_back(faces_as_shells(body));
      builder.Add(compound, written.back().shape);
    }
    const TDF_Label label = shapes->AddShape(compound, false);
    const std::string& part_name = name.empty() && bodies.size() == 1 ? bodies.front().name : name;
    if (!part_name.empty()) {
      TDataStd_Name::Set(label, extended(part_name));
    }
    for (std::size_t i = 0; i < bodies.size(); ++i) {
      const Body& body = written[i];
      for (const TopoDS_Shape& item : items_of(body.shape)) {
        const TDF_Label sub = shapes->AddSubShape(label, item);
        if (!sub.IsNull()) {
          if (!body.name.empty()) {
            TDataStd_Name::Set(sub, extended(body.name));
          }
          if (body.color) {
            colors->SetColor(sub, occt_color(*body.color), XCAFDoc_ColorSurf);
          }
        }
        if (!body.name.empty()) {
          names.push_back(ItemName{item, body.name, top});
        }
      }
      // The faces as the body numbers them (a face put in a shell of its
      // own is the same face).
      add_face_colors(shapes, colors, label, bodies[i]);
    }
    return label;
  }

  // The label of definition `index`, made with the definitions below it
  // the first time.
  TDF_Label make(std::size_t index) {
    if (index >= tree->definitions.size()) {
      throw Error("cannot write the component tree: an instance places a component that is not written");
    }
    if (!labels[index].IsNull()) {
      return labels[index];
    }
    if (making[index]) {
      throw Error("cannot write the component tree: a component is placed inside itself");
    }
    making[index] = true;
    const StepTree::Definition& definition = tree->definitions[index];
    std::vector<TDF_Label> placed;
    for (const StepTree::Instance& instance : definition.instances) {
      placed.push_back(make(instance.definition));
    }
    TDF_Label label;
    if (index != 0 && is_part(definition)) {
      label = part(definition, definition.name, false);
    } else if (index == 0 && is_top_part(definition)) {
      // A design of its own bodies only (mitcad#2861): one top-level part
      // holding them directly, solids and sheets side by side
      // (mitcad#2897), the pieces of a body of several among them
      // (mitcad#2958), named after its one body or else the file.
      label = part(definition, definition.bodies.size() == 1 ? std::string() : top_name, true);
    } else if (index == 0 && definition.instances.empty() &&
               std::all_of(definition.bodies.begin(), definition.bodies.end(), unplaced)) {
      // Bodies that cannot share one part (a body with free edges, or
      // names that would not keep the bodies apart when read back), each
      // written once as it is: a top-level part each.
      for (const Body& body : definition.bodies) {
        add_body(shapes, colors, body);
      }
    } else {
      // An assembly: its instances, then a part per body at each of the
      // body's placements.
      label = shapes->NewShape();
      const std::string& name = index == 0 ? top_name : definition.name;
      if (!name.empty()) {
        TDataStd_Name::Set(label, extended(name));
      }
      for (std::size_t i = 0; i < placed.size(); ++i) {
        const Placement& placement = definition.instances[i].placement;
        const TDF_Label instance = shapes->AddComponent(label, placed[i], location(placement));
        if (!placement.name.empty()) {
          TDataStd_Name::Set(instance, extended(placement.name));
        }
      }
      const std::vector<Placement> once(1);
      for (const Body& body : definition.bodies) {
        const TDF_Label body_part = add_body(shapes, colors, body);
        for (const Placement& placement : body.placements.empty() ? once : body.placements) {
          const TDF_Label instance = shapes->AddComponent(label, body_part, location(placement));
          if (!placement.name.empty()) {
            TDataStd_Name::Set(instance, extended(placement.name));
          }
        }
      }
    }
    making[index] = false;
    labels[index] = label;
    return label;
  }
};

} // namespace

std::vector<ItemName> add_tree(const occ::handle<TDocStd_Document>& document, const StepTree& tree,
                               const std::string& name) {
  if (tree.definitions.empty()) {
    throw Error("cannot write the component tree: it has no design");
  }
  for (const StepTree::Definition& definition : tree.definitions) {
    for (const Body& body : definition.bodies) {
      if (body.shape.IsNull()) {
        throw Error("body '" + body.name + "' has no shape");
      }
    }
  }
  TreeWriter writer(document, tree, name);
  writer.make(0);
  writer.shapes->UpdateAssemblies();
  return std::move(writer.names);
}

std::vector<TopoDS_Shape> written_shapes(const StepTree& tree, std::size_t definition, TopLoc_Location& moved) {
  moved = TopLoc_Location();
  std::vector<TopoDS_Shape> shapes;
  const StepTree::Definition& of = tree.definitions.at(definition);
  const bool in_part = definition == 0 && TreeWriter::is_top_part(of);
  for (const Body& body : of.bodies) {
    if (in_part && !unplaced(body)) {
      moved = location(body.placements.front());
      shapes.push_back(body.shape.Moved(moved));
    } else {
      shapes.push_back(body.shape);
    }
  }
  return shapes;
}

namespace {

std::optional<std::string> name_of(const TDF_Label& label) {
  occ::handle<TDataStd_Name> name;
  if (label.FindAttribute(TDataStd_Name::GetID(), name)) {
    std::string text = utf8(name->Get());
    if (!text.empty()) {
      return text;
    }
  }
  return std::nullopt;
}

std::optional<Color> to_color(const Quantity_Color& color) {
  double r = 0.0;
  double g = 0.0;
  double b = 0.0;
  color.Values(r, g, b, Quantity_TOC_sRGB);
  return Color{r, g, b};
}

// Colour set on a label: surface or generic colour, or the base colour of a
// visual material (mesh formats).
std::optional<Color> color_of(const TDF_Label& label) {
  Quantity_Color color;
  if (XCAFDoc_ColorTool::GetColor(label, XCAFDoc_ColorSurf, color) ||
      XCAFDoc_ColorTool::GetColor(label, XCAFDoc_ColorGen, color)) {
    return to_color(color);
  }
  if (const occ::handle<XCAFDoc_VisMaterial> material =
          XCAFDoc_VisMaterialTool::GetShapeMaterial(label);
      !material.IsNull()) {
    return to_color(material->BaseColor().GetRGB());
  }
  return std::nullopt;
}

struct Collector {
  occ::handle<XCAFDoc_ShapeTool> shapes;
  std::vector<Body> bodies;

  // The colours of the faces of the part `label` that have one: the surface
  // or generic colour of its face sub-shapes. Read from the part's own label,
  // once for the part: the colour tool's search by a shape goes through every
  // part of the document for each face, which made the read of an assembly
  // quadratic in its parts.
  using FaceColors = NCollection_DataMap<TopoDS_Shape, Color, TopTools_ShapeMapHasher>;
  static FaceColors face_colors_of(const TDF_Label& label) {
    FaceColors found;
    NCollection_Sequence<TDF_Label> subs;
    XCAFDoc_ShapeTool::GetSubShapes(label, subs);
    for (const TDF_Label& sub : subs) {
      const TopoDS_Shape face = XCAFDoc_ShapeTool::GetShape(sub);
      Quantity_Color color;
      if (!face.IsNull() && face.ShapeType() == TopAbs_FACE &&
          (XCAFDoc_ColorTool::GetColor(sub, XCAFDoc_ColorSurf, color) ||
           XCAFDoc_ColorTool::GetColor(sub, XCAFDoc_ColorGen, color))) {
        found.Bind(face, *to_color(color));
      }
    }
    return found;
  }

  // The colour most faces of a part's shape have, for files that colour
  // faces instead of solids (IGES, some STEP writers); `colored`: the part's
  // (face_colors_of).
  static std::optional<Color> face_color(const FaceColors& colored, const TopoDS_Shape& shape) {
    if (colored.IsEmpty()) {
      return std::nullopt;
    }
    std::vector<std::pair<Color, int>> counts;
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      const Color* const color = colored.Seek(it.Current());
      if (color == nullptr) {
        continue;
      }
      const Color c = *color;
      auto found = std::find_if(counts.begin(), counts.end(),
                                [&](const std::pair<Color, int>& entry) { return entry.first == c; });
      if (found == counts.end()) {
        counts.emplace_back(c, 1);
      } else {
        ++found->second;
      }
    }
    if (counts.empty()) {
      return std::nullopt;
    }
    return std::max_element(counts.begin(), counts.end(),
                            [](const std::pair<Color, int>& a, const std::pair<Color, int>& b) {
                              return a.second < b.second;
                            })
        ->first;
  }

  // The faces of `shape` (a part's shape, or one of its solids as an
  // explorer finds it in the part's shape) whose own colour, a surface or
  // generic colour on a face sub-shape of the part `label` (as color_of
  // reads it), is not `body_color` (mitcad#2313). The faces are numbered
  // as TopExp::MapShapes finds them in `shape` (Body::face_colors), which
  // moving the shape does not change.
  static std::vector<FaceColor> own_face_colors(const TDF_Label& label, const TopoDS_Shape& shape,
                                                const std::optional<Color>& body_color) {
    NCollection_Sequence<TDF_Label> subs;
    if (!XCAFDoc_ShapeTool::GetSubShapes(label, subs) || subs.IsEmpty()) {
      return {};
    }
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    TopExp::MapShapes(shape, TopAbs_FACE, faces);
    std::vector<std::optional<Color>> own(static_cast<std::size_t>(faces.Extent()));
    for (const TDF_Label& sub : subs) {
      const TopoDS_Shape face = XCAFDoc_ShapeTool::GetShape(sub);
      if (face.IsNull() || face.ShapeType() != TopAbs_FACE) {
        continue;
      }
      const int index = faces.FindIndex(face);
      if (index == 0) {
        continue;
      }
      if (const std::optional<Color> color = color_of(sub)) {
        own[static_cast<std::size_t>(index - 1)] = color;
      }
    }
    std::vector<FaceColor> out;
    for (std::size_t i = 0; i < own.size(); ++i) {
      if (own[i] && !(body_color && *own[i] == *body_color)) {
        out.push_back(FaceColor{i, *own[i]});
      }
    }
    return out;
  }

  static void add(std::vector<Body>& out, std::optional<std::string> name, const TopoDS_Shape& shape,
                  std::optional<Color> color, std::vector<FaceColor> face_colors) {
    if (!name) {
      name = "Body" + std::to_string(out.size() + 1);
    }
    out.push_back(Body{*name, shape, color, {}, std::move(face_colors)});
  }

  // A part, an assembly or an instance's referred shape, placed at `location`.
  void visit(const TDF_Label& label, const TopLoc_Location& location,
             const std::optional<std::string>& instance_name,
             const std::optional<Color>& instance_color, int depth) {
    if (depth > 64) {
      return;
    }
    if (XCAFDoc_ShapeTool::IsAssembly(label)) {
      NCollection_Sequence<TDF_Label> components;
      XCAFDoc_ShapeTool::GetComponents(label, components);
      for (const TDF_Label& component : components) {
        TDF_Label referred;
        if (!XCAFDoc_ShapeTool::GetReferredShape(component, referred)) {
          continue;
        }
        std::optional<Color> color = color_of(component);
        if (!color) {
          color = instance_color;
        }
        visit(referred, location * XCAFDoc_ShapeTool::GetLocation(component),
              name_of(component), color, depth + 1);
      }
      return;
    }
    add_part(bodies, label, location, instance_name, instance_color);
  }

  // The name of a sub-shape of the part `label`, if it has one.
  std::optional<std::string> sub_name(const TDF_Label& label, const TopoDS_Shape& sub_shape) const {
    TDF_Label sub;
    if (shapes->FindSubShape(label, sub_shape, sub)) {
      return name_of(sub);
    }
    return std::nullopt;
  }

  // The name a solid's shell has as a sub-shape of the part `label`.
  std::optional<std::string> shell_name(const TDF_Label& label, const TopoDS_Shape& solid) const {
    for (TopoDS_Iterator it(solid); it.More(); it.Next()) {
      if (it.Value().ShapeType() == TopAbs_SHELL) {
        if (std::optional<std::string> name = sub_name(label, it.Value())) {
          return name;
        }
      }
    }
    return std::nullopt;
  }

  // The sheets of a part's shape (the shells outside its solids and the
  // faces outside any shell) when each has a name of its own as a
  // sub-shape of the part `label`, as the tree writer names the sheets of
  // the bodies it puts side by side in one part (mitcad#2897; sheets of
  // one name are the pieces of one body, mitcad#2958); none otherwise (the
  // sheets stay as the part has them: a part of more sheets than names is
  // no set of bodies written apart).
  std::vector<TopoDS_Shape> named_sheets(const TDF_Label& label, const TopoDS_Shape& shape) const {
    std::vector<TopoDS_Shape> sheets = items_of(shape);
    sheets.erase(sheets.begin(), std::find_if(sheets.begin(), sheets.end(), [](const TopoDS_Shape& item) {
                   return item.ShapeType() != TopAbs_SOLID;
                 }));
    for (const TopoDS_Shape& sheet : sheets) {
      if (!sub_name(label, sheet)) {
        return {};
      }
    }
    return sheets;
  }

  // The bodies of a part (a label that is no assembly) placed at
  // `location`, appended to `out`.
  void add_part(std::vector<Body>& out, const TDF_Label& label, const TopLoc_Location& location,
                const std::optional<std::string>& instance_name, const std::optional<Color>& instance_color) {
    const TopoDS_Shape shape = XCAFDoc_ShapeTool::GetShape(label);
    if (shape.IsNull()) {
      return;
    }
    // Part names (products) are more meaningful than instance names.
    std::optional<std::string> name = name_of(label);
    if (!name) {
      name = instance_name;
    }
    const std::optional<Color> part_color = color_of(label);

    // A part of several solids gives a body per solid; sheets that carry
    // names of their own are bodies of their own beside them (mitcad#2897).
    const std::vector<TopoDS_Shape> solids = solids_of(shape);
    const std::vector<TopoDS_Shape> sheets = named_sheets(label, shape);
    if (solids.size() + sheets.size() <= 1) {
      std::optional<Color> color = instance_color ? instance_color
                                   : part_color   ? part_color
                                                  : face_color(face_colors_of(label), shape);
      add(out, name, shape.Moved(location), color, own_face_colors(label, shape, color));
      return;
    }
    std::vector<TopoDS_Shape> items = solids;
    items.insert(items.end(), sheets.begin(), sheets.end());
    // The pieces of one body (mitcad#2958): the items that carry the same
    // piece name are one body, in the order their first item comes.
    std::vector<std::vector<std::size_t>> groups;
    std::vector<std::optional<std::string>> keys;
    for (std::size_t i = 0; i < items.size(); ++i) {
      std::optional<std::string> key = piece_name(label, items[i], solids.size());
      const auto same = key ? std::find(keys.begin(), keys.end(), key) : keys.end();
      if (same != keys.end()) {
        groups[static_cast<std::size_t>(same - keys.begin())].push_back(i);
        continue;
      }
      groups.push_back({i});
      keys.push_back(std::move(key));
    }
    const FaceColors colored = part_color ? FaceColors() : face_colors_of(label);
    for (std::size_t g = 0; g < groups.size(); ++g) {
      const std::size_t i = groups[g].front();
      TopoDS_Shape piece = items[i];
      if (groups[g].size() > 1) {
        BRep_Builder builder;
        TopoDS_Compound compound;
        builder.MakeCompound(compound);
        for (const std::size_t j : groups[g]) {
          builder.Add(compound, items[j]);
        }
        piece = compound;
      }
      std::optional<std::string> solid_name;
      std::optional<Color> solid_color;
      TDF_Label sub;
      if (shapes->FindSubShape(label, items[i], sub)) {
        solid_name = name_of(sub);
        solid_color = color_of(sub);
      }
      if (!solid_name && solids.size() == 1 && i == 0) {
        // The reader names a solid's own item only in a part of several
        // solids; the writer names the solid's shell too.
        solid_name = shell_name(label, items[i]);
      }
      if (groups.size() == 1 && name) {
        // All the items are one body: the part's (mitcad#2958).
        solid_name = name;
      }
      if (!solid_color && !part_color) {
        solid_color = face_color(colored, piece);
      }
      if (!solid_name && name) {
        solid_name = g == 0 ? *name : *name + " (" + std::to_string(g + 1) + ")";
      }
      std::optional<Color> color = instance_color ? instance_color
                                   : solid_color  ? solid_color
                                                  : part_color;
      add(out, solid_name, piece.Moved(location), color, own_face_colors(label, piece, color));
    }
  }

  // The name the tree writer gives each piece (solid or sheet) of a body
  // in a part that holds several (mitcad#2958): a sheet's own name; a
  // solid's when its shell carries the same name too, as the writer names
  // both (other files' solids that share a name stay bodies of their own);
  // a lone solid's shell's (the reader names a solid's own item only in a
  // part of several solids). None for an item without one.
  std::optional<std::string> piece_name(const TDF_Label& label, const TopoDS_Shape& item,
                                        std::size_t solid_count) const {
    if (item.ShapeType() != TopAbs_SOLID) {
      return sub_name(label, item);
    }
    std::optional<std::string> shell = shell_name(label, item);
    if (solid_count == 1) {
      return shell;
    }
    std::optional<std::string> own = sub_name(label, item);
    if (own && shell && *own == *shell) {
      return own;
    }
    return std::nullopt;
  }
};

// A location as a placement, or nothing when it is not a rotation and a
// translation (a mirror or a scale).
std::optional<Placement> rigid_placement(const TopLoc_Location& location) {
  const gp_Trsf trsf = location.Transformation();
  if (std::abs(trsf.ScaleFactor() - 1.0) > 1e-9) {
    return std::nullopt;
  }
  const gp_Mat matrix = trsf.VectorialPart();
  if (matrix.Determinant() <= 0.0) {
    return std::nullopt;
  }
  Placement placement;
  for (int r = 0; r < 3; ++r) {
    for (int c = 0; c < 3; ++c) {
      placement.rotation[static_cast<std::size_t>(r)][static_cast<std::size_t>(c)] = matrix.Value(r + 1, c + 1);
    }
  }
  const gp_XYZ translation = trsf.TranslationPart();
  placement.translation = {translation.X(), translation.Y(), translation.Z()};
  return placement;
}

// Builds the structure of a document (document_assembly): each label once
// as a node, the instances of assemblies, and the colours each part's
// instances give it along every path from the top.
struct StructureBuilder {
  Collector collector;
  StepAssembly assembly;
  std::map<std::string, std::size_t> nodes_by_label;
  // Per node: the colour each of its instances sets itself (none for one
  // without), and the colours the paths from the top give a part.
  std::vector<std::vector<std::optional<Color>>> own_colors;
  std::vector<std::vector<std::optional<Color>>> path_colors;
  std::vector<std::optional<Color>> root_colors;

  static std::string entry(const TDF_Label& label) {
    TCollection_AsciiString text;
    TDF_Tool::Entry(label, text);
    return text.ToCString();
  }

  std::size_t new_node(std::string name) {
    assembly.nodes.push_back(StepAssembly::Node{std::move(name), {}, {}, {}});
    own_colors.emplace_back();
    path_colors.emplace_back();
    return assembly.nodes.size() - 1;
  }

  // The node of a label, made (with the nodes below it) the first time.
  std::size_t node(const TDF_Label& label, const std::optional<std::string>& instance_name, int depth) {
    const std::string key = entry(label);
    if (const auto found = nodes_by_label.find(key); found != nodes_by_label.end()) {
      return found->second;
    }
    std::optional<std::string> name = name_of(label);
    if (!name) {
      name = instance_name;
    }
    const std::size_t index = new_node(name.value_or(std::string()));
    nodes_by_label.emplace(key, index);
    if (!XCAFDoc_ShapeTool::IsAssembly(label)) {
      std::vector<Body> bodies;
      collector.add_part(bodies, label, TopLoc_Location(), instance_name, std::nullopt);
      assembly.nodes[index].bodies = std::move(bodies);
      return index;
    }
    std::vector<StepAssembly::Instance> instances;
    std::vector<std::optional<Color>> colors;
    components(label, depth, instances, colors);
    assembly.nodes[index].instances = std::move(instances);
    own_colors[index] = std::move(colors);
    return index;
  }

  // The instances of an assembly's components, with the colours they set.
  void components(const TDF_Label& label, int depth, std::vector<StepAssembly::Instance>& instances,
                  std::vector<std::optional<Color>>& colors) {
    if (depth > 64) {
      return;
    }
    NCollection_Sequence<TDF_Label> parts;
    XCAFDoc_ShapeTool::GetComponents(label, parts);
    for (const TDF_Label& component : parts) {
      TDF_Label referred;
      if (!XCAFDoc_ShapeTool::GetReferredShape(component, referred)) {
        continue;
      }
      const std::optional<Color> color = color_of(component);
      instances.push_back(
          instance(referred, XCAFDoc_ShapeTool::GetLocation(component), name_of(component), color, depth + 1));
      colors.push_back(color);
    }
  }

  // An instance of `referred` at `location`: a node of its own, holding
  // the bodies moved there as document_bodies moves them, when the
  // location is not rigid.
  StepAssembly::Instance instance(const TDF_Label& referred, const TopLoc_Location& location,
                                  const std::optional<std::string>& instance_name,
                                  const std::optional<Color>& own_color, int depth) {
    StepAssembly::Instance made;
    if (const std::optional<Placement> rigid = rigid_placement(location)) {
      made.node = node(referred, instance_name, depth);
      made.placement = *rigid;
    } else {
      std::vector<Body> placed;
      std::swap(placed, collector.bodies);
      collector.visit(referred, location, instance_name, own_color, depth);
      std::swap(placed, collector.bodies);
      const std::optional<std::string> name = name_of(referred);
      made.node = new_node(name ? *name : instance_name.value_or(std::string()));
      assembly.nodes[made.node].bodies = std::move(placed);
    }
    made.placement.name = instance_name.value_or(std::string());
    return made;
  }

  // The colours that the instances along every path from the top give the
  // parts below `index` (`inherited`: the path's colour so far), as
  // document_bodies colours them; at most `budget` paths are walked.
  void gather_colors(std::size_t index, const std::optional<Color>& inherited, int depth, std::size_t& budget) {
    if (depth > 64 || budget == 0) {
      return;
    }
    --budget;
    const std::vector<StepAssembly::Instance>& instances = assembly.nodes[index].instances;
    if (instances.empty()) {
      path_colors[index].push_back(inherited);
      return;
    }
    for (std::size_t i = 0; i < instances.size(); ++i) {
      const std::optional<Color>& own = own_colors[index][i];
      gather_colors(instances[i].node, own ? own : inherited, depth + 1, budget);
    }
  }

  // An assembly that only places one part once is that part (a body
  // written as a compound comes back as a product holding one solid's
  // product): its node takes the part's bodies, moved where the instance
  // puts them, named after the assembly when there is one body.
  void collapse_single_parts() {
    for (std::size_t n = 0; n < assembly.nodes.size(); ++n) {
      StepAssembly::Node& node_ref = assembly.nodes[n];
      if (!node_ref.bodies.empty() || node_ref.instances.size() != 1) {
        continue;
      }
      const StepAssembly::Instance only = node_ref.instances.front();
      if (only.node == n || !assembly.nodes[only.node].instances.empty()) {
        continue;
      }
      const std::vector<Body>& part_bodies = assembly.nodes[only.node].bodies;
      const TopLoc_Location moved = location(only.placement);
      std::vector<Body> bodies;
      for (const Body& body : part_bodies) {
        Body copy = body;
        copy.shape = body.shape.Moved(moved);
        if (!copy.color) {
          copy.color = own_colors[n].front();
        }
        if (part_bodies.size() == 1 && !node_ref.name.empty()) {
          copy.name = node_ref.name;
        }
        bodies.push_back(std::move(copy));
      }
      node_ref.bodies = std::move(bodies);
      node_ref.instances.clear();
      own_colors[n].clear();
    }
  }

  // A part's bodies take the colour its instances give it where they all
  // give the same one (an instance's colour comes first in
  // document_bodies); otherwise a body without a colour takes the first
  // one an instance gives.
  void apply_colors() {
    for (std::size_t n = 0; n < assembly.nodes.size(); ++n) {
      const std::vector<std::optional<Color>>& colors = path_colors[n];
      if (colors.empty()) {
        continue;
      }
      const bool same = std::all_of(colors.begin(), colors.end(), [&](const std::optional<Color>& c) {
        return c && colors.front() && *c == *colors.front();
      });
      std::optional<Color> first;
      for (const std::optional<Color>& c : colors) {
        if (c) {
          first = c;
          break;
        }
      }
      for (Body& body : assembly.nodes[n].bodies) {
        if (same) {
          body.color = colors.front();
        } else if (!body.color) {
          body.color = first;
        }
      }
    }
  }
};

} // namespace

std::vector<Body> document_bodies(const occ::handle<TDocStd_Document>& document) {
  Collector collector;
  collector.shapes = XCAFDoc_DocumentTool::ShapeTool(document->Main());
  NCollection_Sequence<TDF_Label> roots;
  collector.shapes->GetFreeShapes(roots);
  for (const TDF_Label& root : roots) {
    collector.visit(root, TopLoc_Location(), std::nullopt, std::nullopt, 0);
  }
  return std::move(collector.bodies);
}

std::optional<StepAssembly> document_assembly(const occ::handle<TDocStd_Document>& document) {
  StructureBuilder builder;
  builder.collector.shapes = XCAFDoc_DocumentTool::ShapeTool(document->Main());
  NCollection_Sequence<TDF_Label> roots;
  builder.collector.shapes->GetFreeShapes(roots);
  bool any_assembly = false;
  for (const TDF_Label& root : roots) {
    any_assembly = any_assembly || XCAFDoc_ShapeTool::IsAssembly(root);
  }
  if (!any_assembly) {
    return std::nullopt;
  }
  StepAssembly& assembly = builder.assembly;
  const bool top_assembly = roots.Size() == 1;
  if (top_assembly) {
    // The top assembly is the design itself.
    builder.components(roots.First(), 0, assembly.roots, builder.root_colors);
  } else {
    for (const TDF_Label& root : roots) {
      assembly.roots.push_back(builder.instance(root, TopLoc_Location(), std::nullopt, std::nullopt, 0));
      builder.root_colors.emplace_back();
    }
  }
  builder.collapse_single_parts();
  std::size_t budget = 1000000;
  for (std::size_t i = 0; i < assembly.roots.size(); ++i) {
    builder.gather_colors(assembly.roots[i].node, builder.root_colors[i], 0, budget);
  }
  // A file that places one part once has no structure worth keeping.
  std::size_t placed = 0;
  for (const std::vector<std::optional<Color>>& paths : builder.path_colors) {
    placed += paths.size();
  }
  if (placed < 2) {
    return std::nullopt;
  }
  // Top shapes that are each one part placed once (bodies written as
  // compounds, each a product holding its solid) are no assembly: the
  // structure is kept for a top assembly, a sub-assembly or a part placed
  // more than once.
  bool kept = top_assembly;
  for (const StepAssembly::Instance& root : assembly.roots) {
    kept = kept || !assembly.nodes[root.node].instances.empty();
  }
  for (const std::vector<std::optional<Color>>& paths : builder.path_colors) {
    kept = kept || paths.size() > 1;
  }
  if (!kept) {
    return std::nullopt;
  }
  builder.apply_colors();
  return std::move(builder.assembly);
}

} // namespace detail

std::vector<Body> placed_bodies(const std::vector<Body>& bodies) {
  std::vector<Body> out;
  for (const Body& body : bodies) {
    if (body.placements.empty()) {
      out.push_back(body);
      continue;
    }
    for (std::size_t i = 0; i < body.placements.size(); ++i) {
      const Placement& placement = body.placements[i];
      Body copy;
      copy.name = body.name;
      if (body.placements.size() > 1) {
        copy.name += " (" + (placement.name.empty() ? std::to_string(i + 1) : placement.name) + ")";
      }
      copy.color = body.color;
      copy.face_colors = body.face_colors;
      if (placement.is_identity()) {
        copy.shape = body.shape;
      } else {
        BRep_Builder builder;
        TopoDS_Compound compound;
        builder.MakeCompound(compound);
        builder.Add(compound, body.shape.Moved(detail::location(placement)));
        copy.shape = compound;
      }
      out.push_back(std::move(copy));
    }
  }
  return out;
}

} // namespace mitcad::io
